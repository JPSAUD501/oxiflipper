// SPDX-License-Identifier: GPL-3.0-only

//! What the device is on the cable only now and then, such as a disk. Its code comes from the card each time that the cable
//! begins with it, and is in the arena until the cable has something else.

use core::marker::PhantomData;

use embassy_futures::select::{Either, select};
use embassy_time::Timer;
use oxiflipper_modules::Refusal;

use super::cable::{Role, Stage, TRIES_AGAIN, Users};
use crate::{
    arena::Arena,
    card::Keeper,
    piece::{Brought, Name, Piece, bring},
    placed::Placed,
};

/// The role of `of`, whose code is in the piece `P`.
pub struct AtCable<P, R: 'static> {
    pub of: &'static R,
    arena: &'static Arena,
    keeper: &'static Keeper,
    code: PhantomData<P>,
}

impl<P, R> AtCable<P, R> {
    pub const fn new(of: &'static R, arena: &'static Arena, keeper: &'static Keeper) -> Self {
        Self { of, arena, keeper, code: PhantomData }
    }
}

impl<P, R> Role for AtCable<P, R>
where
    P: for<'j> Piece<Job<'j> = (Stage<'j>, &'j R), Done = ()>,
{
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        Placed::new(arena, move || async move {
            let code = bring_for(Name::of::<P>(), stage.users, self.arena, self.keeper).await;
            if let Some(code) = code.and_then(Brought::of::<P>) {
                code.perform((stage, self.of)).await;
            }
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
