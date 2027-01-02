// SPDX-License-Identifier: GPL-3.0-only

//! What the device is on the cable only now and then, such as a disk. Its code comes from the card each time that the cable
//! begins with it, and is in the arena until the cable has something else.

use core::{marker::PhantomData, ptr::NonNull};

use embassy_futures::select::{Either, select};
use embassy_time::Timer;
use oxiflipper_modules::Refusal;

use super::cable::{Role, Stage, TRIES_AGAIN, Users};
use crate::{
    arena::Arena,
    card::Keeper,
    piece::{Brought, Loaded, Name, Performs, Piece, bring},
    placed::Placed,
};

/// What the device can be at the cable with the code of the piece `P`, and `of` is what that has together with its job.
pub struct AtCable<P, R: 'static> {
    pub of: &'static R,
    /// The same, as the cable has it. Only the firmware makes a `dyn Role` of this: the cable keeps that until it looks
    /// again, which may be after a piece that made it is gone.
    pub role: Comes,
    code: PhantomData<P>,
}

/// A role whose code comes from the card. It is the same for all of them, so the flash has it once.
pub struct Comes {
    keeper: &'static Keeper,
    name: Name,
    of: NonNull<()>,
    begin: for<'s> unsafe fn(Brought, Stage<'s>, NonNull<()>) -> Performs<'s, ()>,
}

impl<P, R: 'static> AtCable<P, R>
where
    P: for<'j> Piece<Job<'j> = (Stage<'j>, &'j R), Done = ()>,
{
    pub fn new(of: &'static R, keeper: &'static Keeper) -> Self {
        /// Nothing in here depends on which piece or what it is, so the linker makes one of all.
        ///
        /// # Safety
        /// The code is that of `P`, and the address of an `R` that is there for good.
        unsafe fn begin<'s, P, R: 'static>(code: Brought, stage: Stage<'s>, of: NonNull<()>) -> Performs<'s, ()>
        where
            P: for<'j> Piece<Job<'j> = (Stage<'j>, &'j R), Done = ()>,
        {
            // SAFETY: as above.
            let (code, of): (Loaded<P>, &'static R) = unsafe { (Loaded::known(code), of.cast().as_ref()) };
            code.perform((stage, of))
        }
        let role = Comes { keeper, name: Name::of::<P>(), of: NonNull::from(of).cast(), begin: begin::<P, R> };
        Self { of, role, code: PhantomData }
    }
}

impl Role for Comes {
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'static Arena) -> Option<Placed<'s>> {
        Placed::new(arena, move || async move {
            let Some(code) = bring_for(self.name, stage.users, arena, self.keeper).await else { return };
            // SAFETY: it was brought by the name of the piece that `new` made this for, and `of` is of the same `R`, which is there
            // for good.
            unsafe { (self.begin)(code, stage, self.of) }.await;
        })
    }
}

/// None when the cable is somebody else's before the code comes.
async fn bring_for(name: Name, users: &Users, arena: &'static Arena, keeper: &'static Keeper) -> Option<Brought> {
    loop {
        match bring(name, arena, keeper).await {
            Ok(code) => {
                users.has_room(true);
                return Some(code);
            }
            Err(Refusal::NoRoom) => {}
            Err(_) => defmt::warn!("the card does not have the code for the cable"),
        }
        users.has_room(false);
        if let Either::First(()) = select(users.recalled(), Timer::after(TRIES_AGAIN)).await {
            return None;
        }
    }
}

/// Makes a piece of the code of each of these roles.
#[allow(unused_macros, reason = "only a program that has its roles on the card makes them so")]
macro_rules! at_cable {
    ($($Piece:ident, $name:literal, $Role:ty $(as $As:ty)?, owns $($file:literal)*;)+) => {
        $(
            pub struct $Piece;
            $crate::piece::piece!($Piece, $name, owns $($file)*);

            // SAFETY: what stays is what a job and its role tell each other, which are bytes, numbers and the waker of the
            // executor. The device on the wires, which leads to the role, is in the errand itself.
            unsafe impl $crate::piece::Piece for $Piece {
                type Job<'j> = ($crate::platform::cable::Stage<'j>, &'j $Role);
                type Done = ();

                async fn perform((stage, role): Self::Job<'_>) {
                    <$Role as $crate::platform::cable::Acts$(<$As>)?>::act(role, stage).await
                }
            }
        )+
    };
}
#[allow(unused_imports, reason = "only a program that has its roles on the card makes them so")]
pub(crate) use at_cable;
