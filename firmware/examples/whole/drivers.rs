// SPDX-License-Identifier: GPL-3.0-only

//! What every driver of the hardware for an app has to say, and the one for the pins, which `wires_test` brings from the card
//! too.

use core::convert::Infallible;

use embassy_futures::join::join;
use oxiflipper_kit::{Missing, Refusal};
use oxiflipper_modules::Refusal as Unused;
use oxiflipper_sandbox::{Window, trouble};
use oxiflipper_stays::Stays;
use oxiflipper_storage::Error;

use crate::{
    arena::Arena,
    ports::app_wires::{AppWires, Room},
    shared::Shared,
};

/// What comes of a driver, which is only why there is none.
pub type Driven = Result<Infallible, Refusal>;

pub const NO_ROOM: Refusal = Refusal::Missing(Missing::Memory);

/// The same, as it comes out of a piece.
pub struct Ended(pub Refusal);

// It is numbers.
impl Stays for Ended {}

impl From<Driven> for Ended {
    fn from(driven: Driven) -> Self {
        let Err(why) = driven;
        Self(why)
    }
}

/// Why the code of a driver did not come.
pub fn unread(why: Unused<Error>) -> Refusal {
    match why {
        Unused::NoRoom => NO_ROOM,
        Unused::Unread(error) if error != Error::NotFound => Refusal::File(trouble(error)),
        _ => Refusal::Missing(Missing::Driver),
    }
}

pub async fn wires(name: &str, window: &Window, shared: &'static Shared, arena: &'static Arena) -> Driven {
    let wires = AppWires::new(name, shared, arena);
    let mut room = Room::Empty;
    match join(wires.serve(window, &mut room), wires.keep()).await.0 {}
}
