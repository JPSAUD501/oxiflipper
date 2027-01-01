// SPDX-License-Identifier: GPL-3.0-only

//! Code that is compiled with the firmware and is not in its flash: it comes from the card for one errand, calls the
//! functions in the flash directly, and its memory is free again when the errand is over. How `cargo cut` makes the two
//! out of one program, and what belongs in a piece, is in docs/architecture/pieces.md.
//!
//! Only a [`Loaded`] runs one, and only [`load`] and [`Brought::of`] give that. The firmware leads to a piece in no other
//! way, so the linker leaves it out. A program that `cargo cut` does not make has no files for its pieces, so there they are
//! in the flash.

#![cfg_attr(not(cut), allow(dead_code, reason = "what reads a piece is only for a program that has them on the card"))]

use core::{
    alloc::Layout,
    arch::asm,
    future::Future,
    marker::PhantomData,
    mem,
    pin::Pin,
    ptr::{self, NonNull},
    task::{Context, Poll},
};

use oxiflipper_firmware_modules::Begun;
use oxiflipper_modules::{ALIGN, Build, Listed, Manifest, Refusal};
use oxiflipper_stays::Stays;
use oxiflipper_storage::Error;

#[cfg(cut)]
use crate::kept::Kept;
use crate::{
    arena::{Arena, Block, Noted},
    card::Keeper,
    from_card::FromCard,
    loader::read_code,
};

/// Something to do whose code is on the card.
///
/// # Safety
/// What `perform` leaves behind through the references of its job leads to nothing in the piece: no fixed words, no table
/// and no function. What is [`Stays`] never does.
pub unsafe trait Piece: Cut {
    type Job<'j>;
    type Done: Stays;

    /// Never to be called from the firmware, which would then have all of it: `cargo cut` finds that.
    fn perform(job: Self::Job<'_>) -> impl Future<Output = Self::Done>;
}

/// That it is a piece of its own, which [`piece!`] says.
pub trait Cut: Sized + 'static {
    fn record() -> &'static Record;
    #[cfg(not(cut))]
    fn head() -> &'static Head<Self>
    where
        Self: Piece;
}

/// What the flash has of a piece. `cargo cut` writes the numbers once the program is linked. Without that they are all 0, and
/// then nothing is loaded.
#[repr(C)]
pub struct Record {
    listed: Listed,
    /// How many bytes the errand takes while it goes on.
    work: u32,
}

impl Record {
    pub const fn empty(name: &'static str) -> Self {
        Self { listed: Listed { name, hash: [0; 32], image: 0, cold: 0, zeros: 0, moves: 0 }, work: 0 }
    }
}

/// Which pieces belong to this firmware. `cargo cut` writes it too.
#[unsafe(export_name = "pieces.build")]
#[unsafe(link_section = ".rodata.pieces.build")]
static BUILD: Build = Build(*b"cargo cut writes");

/// The same place, of which the compiler does not know any more what is there: it saw it before `cargo cut` filled it in.
fn as_it_is<T>(place: &'static T) -> &'static T {
    let mut at: *const T = place;
    // SAFETY: it is no instruction at all. The compiler only learns that `at` may be another one now, and it is the same.
    unsafe {
        asm!("/* {at} */", at = inout(reg) at, options(pure, readonly, nostack, preserves_flags));
        &*at
    }
}

/// The start of a piece, which is the start of its image too.
#[repr(C)]
pub struct Head<P: Piece> {
    /// How many bytes the errand takes, and what its place has to be a multiple of. `cargo cut` reads both.
    size: usize,
    align: usize,
    begin: Begin<P>,
}

type Doing<P> = dyn Future<Output = <P as Piece>::Done>;
type Begin<P> = unsafe fn(NonNull<u8>, <P as Piece>::Job<'static>) -> NonNull<Doing<P>>;

impl<P: Piece> Head<P> {
    pub const fn new() -> Self {
        /// Nobody can write down the type of a future, but the compiler can find it out.
        const fn room<J, F>(_: fn(J) -> F) -> Layout {
            Layout::new::<F>()
        }
        let room = room(P::perform);
        Self { size: room.size(), align: room.align(), begin: begin::<P> }
    }
}

unsafe fn begin<P: Piece>(place: NonNull<u8>, job: P::Job<'static>) -> NonNull<Doing<P>> {
    fn put<F: Future>(place: NonNull<u8>, doing: impl FnOnce() -> F) -> NonNull<F> {
        let place = place.cast();
        // SAFETY: as for `begin`, and the head has the size of the same future.
        unsafe { place.write(doing()) };
        place
    }
    put(place, || P::perform(job))
}

/// Makes a type a [`Piece`] of its own, with the name of its file. What `owns` names is only for it: when something of these
/// files is in the firmware too, `cargo cut` says which, and who called it.
macro_rules! piece {
    ($Piece:ty, $name:literal, owns $($file:literal)*) => {
        impl $crate::piece::Cut for $Piece {
            fn record() -> &'static $crate::piece::Record {
                #[unsafe(export_name = concat!($name, ".record"))]
                #[unsafe(link_section = concat!(".rodata.", $name, ".record"))]
                static RECORD: $crate::piece::Record = $crate::piece::Record::empty($name);
                &RECORD
            }

            #[cfg(not(cut))]
            fn head() -> &'static $crate::piece::Head<Self> {
                const { &$crate::piece::Head::new() }
            }
        }

        const _: () = {
            mod of_it {
                use super::*;

                #[unsafe(export_name = $name)]
                #[unsafe(link_section = concat!(".rodata.", $name))]
                static HEAD: $crate::piece::Head<$Piece> = $crate::piece::Head::new();

                const WORDS: &str = concat!($($file, "\n"),*);
                #[unsafe(export_name = concat!($name, ".owns"))]
                #[unsafe(link_section = concat!(".rodata.", $name, ".owns"))]
                static OWNS: [u8; WORDS.len()] = *WORDS.as_bytes().first_chunk().unwrap();

                // For the compiler somebody leads to them, and for the linker nobody does, who has to leave them out. Both
                // would keep what is `#[used]`.
                core::arch::global_asm!(
                    concat!(".section .rodata.", $name, ".asked, \"a\""),
                    ".word {head}",
                    ".word {owns}",
                    ".text",
                    head = sym HEAD,
                    owns = sym OWNS,
                );
            }
        };
    };
}
pub(crate) use piece;

/// Which piece, for whoever brings any of them.
#[derive(Clone, Copy)]
pub struct Name {
    record: &'static Record,
    /// Where it is in the flash, and what its errand takes.
    #[cfg(not(cut))]
    head: (NonNull<u8>, usize, usize),
}

impl Name {
    pub fn of<P: Piece>() -> Self {
        #[cfg(not(cut))]
        let head = P::head();
        Self {
            record: P::record(),
            #[cfg(not(cut))]
            head: (NonNull::from(head).cast(), head.size, head.align),
        }
    }
}

/// A piece that is in memory, checked and ready to run once. It may be any.
pub struct Brought {
    record: &'static Record,
    head: NonNull<u8>,
    code: Code,
}

/// The same, when the compiler knows which one it is.
pub struct Loaded<P>(Brought, PhantomData<fn() -> P>);

struct Code {
    // It goes before the memory does.
    _noted: Option<Noted>,
    block: Block<'static>,
    /// Where the errand goes in the block, behind the code.
    place: usize,
}

/// An errand that goes on. When this ends or is dropped, the errand goes first and its code after it.
pub struct Performs<'j, T> {
    begun: Begun<'j, T>,
    _code: Code,
}

pub async fn load<P: Piece>(arena: &'static Arena, keeper: &'static Keeper) -> Result<Loaded<P>, Refusal<Error>> {
    Ok(Loaded(bring(Name::of::<P>(), arena, keeper).await?, PhantomData))
}

/// Brings one from the card. It is at the far end of the arena, beside what is open.
#[cfg(cut)]
pub async fn bring(name: Name, arena: &'static Arena, keeper: &'static Keeper) -> Result<Brought, Refusal<Error>> {
    // What it takes meanwhile is in the arena too, or each task with a piece would always have room for it.
    let mut comes = Kept::new(arena, || read(name.record, arena, keeper)).ok_or(Refusal::NoRoom)?;
    let code = comes.pinned().await?;
    // What `cargo cut` puts first is its head.
    Ok(Brought { record: name.record, head: code.block.start(), code })
}

/// Only has the memory for the errand.
#[cfg(not(cut))]
pub async fn bring(name: Name, arena: &'static Arena, _: &'static Keeper) -> Result<Brought, Refusal<Error>> {
    let (head, size, align) = name.head;
    let room = Layout::from_size_align(size, align).map_err(|_| Refusal::NoRoom)?;
    let block = arena.block_beside(room).ok_or(Refusal::NoRoom)?;
    Ok(Brought { record: name.record, head, code: Code { _noted: None, block, place: 0 } })
}

async fn read(record: &'static Record, arena: &'static Arena, keeper: &'static Keeper) -> Result<Code, Refusal<Error>> {
    let Record { listed, work } = as_it_is(record);
    if listed.image == 0 {
        return Err(Refusal::Unknown);
    }
    let code = Layout::from_size_align(listed.room(), ALIGN);
    let work = Layout::from_size_align(*work as usize, ALIGN);
    let whole = code.and_then(|code| code.extend(work?));
    let (whole, place) = whole.map_err(|_| Refusal::NoRoom)?;

    let mut files = keeper.files().await;
    let mut file = FromCard::open(&mut files, listed.name).await.map_err(Refusal::Unread)?;
    let mut block = arena.block_beside(whole).ok_or(Refusal::NoRoom)?;
    let start = block.start();
    let manifest = Manifest { build: *as_it_is(&BUILD), lent: &[], modules: &[] };
    read_code(&manifest, listed, &mut file, block.bytes(), start).await?;
    let noted = Noted::new(listed, start.addr().get() as u32);
    Ok(Code { _noted: Some(noted), block, place })
}

impl Brought {
    /// None when it is another piece.
    pub fn of<P: Piece>(self) -> Option<Loaded<P>> {
        ptr::eq(self.record, P::record()).then_some(Loaded(self, PhantomData))
    }
}

impl<P: Piece> Loaded<P> {
    pub fn perform(self, job: P::Job<'_>) -> Performs<'_, P::Done> {
        let Self(Brought { head, code, .. }, _) = self;
        // SAFETY: only the lifetime is another one, and `Performs` has the right one again.
        let job = unsafe { extend::<P>(job) };
        // SAFETY: `bring` compared all bytes with what `cargo cut` made of this same program, and said where the head is. It
        // stays there for as long as the code.
        let head = unsafe { head.cast::<Head<P>>().as_ref() };
        // SAFETY: the record has the size that the head says, and nobody else has that place. Both stay until the errand is
        // dropped, which is before the code.
        let begun = unsafe { Begun::new((head.begin)(code.block.start().add(code.place), job)) };
        Performs { begun, _code: code }
    }
}

impl<T> Future for Performs<'_, T> {
    type Output = T;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        Pin::new(&mut self.begun).poll(cx)
    }
}

/// # Safety
/// It is not used for longer than the lifetime that it has.
unsafe fn extend<P: Piece>(job: P::Job<'_>) -> P::Job<'static> {
    let job = mem::ManuallyDrop::new(job);
    // SAFETY: the types differ only in a lifetime, and the one of before is not dropped.
    unsafe { (&raw const job).cast::<P::Job<'static>>().read() }
}
