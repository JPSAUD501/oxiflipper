// SPDX-License-Identifier: GPL-3.0-only

//! How the code that drives the hardware for an app comes from the card, and the one for the pins, which `wires_test` brings
//! from there too.

use core::{convert::Infallible, future::Future};

use embassy_futures::join::join;
use oxiflipper_kit::{Missing, Refusal};
use oxiflipper_modules::Refusal as Unused;
use oxiflipper_sandbox::{Can, Window, trouble};
use oxiflipper_storage::Error;

use crate::{
    arena::Arena,
    card::Keeper,
    piece::{Piece, load},
    ports::app_wires::{AppWires, Room},
    shared::Shared,
};

/// What comes of a driver, which is only why there is none.
pub type Driven = Result<Infallible, Refusal>;

pub const NO_ROOM: Refusal = Refusal::Missing(Missing::Memory);

/// Brings a driver when the app asks for the first of what it can, and it is there until the app is gone. Whoever drives
/// says in the window why it cannot, and after that the app may ask again.
pub async fn bring<'j, P, J>(
    window: &Window,
    can: Can,
    (arena, keeper): (&'static Arena, &'static Keeper),
    job: J,
) -> Infallible
where
    P: Piece<Job<'j> = J, Done = ()>,
    J: Copy,
{
    loop {
        window.lacks(can).await;
        match load::<P>(arena, keeper).await {
            Ok(code) => code.perform(job).await,
            Err(Unused::NoRoom) => window.cannot(NO_ROOM),
            Err(Unused::Unread(error)) if error != Error::NotFound => window.cannot(Refusal::File(trouble(error))),
            Err(_) => window.cannot(Refusal::Missing(Missing::Driver)),
        }
    }
}

/// The drivers of one kind never end while the app is open.
pub async fn both(one: impl Future<Output = Infallible>, other: impl Future<Output = Infallible>) -> Driven {
    match join(one, other).await.0 {}
}

pub async fn wires(name: &str, window: &Window, shared: &'static Shared, arena: &'static Arena) -> Driven {
    let wires = AppWires::new(name, shared, arena);
    let mut room = Room::Empty;
    both(wires.serve(window, &mut room), wires.keep()).await
}
