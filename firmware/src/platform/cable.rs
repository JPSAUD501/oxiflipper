// SPDX-License-Identifier: GPL-3.0-only

//! The owner of the cable. It is the only one that has the wires, and it plays one role at a time: the one that
//! [`Users`] says.

use embassy_futures::select::{Either, select};
use embassy_time::{Duration, Timer};
use oxiflipper_usb::{ENDS_WITHIN, Serial};

use crate::{arena::Arena, placed::Placed, usb::Cable};

/// Who has the cable, and for which role.
pub type Users = oxiflipper_usb::Users<&'static dyn Role>;
#[allow(dead_code, reason = "no job wants the cable yet, but the example has one of each")]
pub type Claim<'u> = oxiflipper_usb::Claim<'u, &'static dyn Role>;
/// A program on the command line.
#[allow(dead_code, reason = "as above")]
pub type Guest<'u> = oxiflipper_usb::Guest<'u, &'static dyn Role>;
pub type Stage<'s> = crate::usb::Stage<'s, &'static dyn Role>;

/// Something that the device can be on the cable. Whoever wants that has one of these for good, with what goes from the
/// job to the role and back, and [claims](Users::claim) the cable for it.
pub trait Role {
    /// The device is this until the work ends by itself or is dropped, and all that it needs for that is in the arena.
    /// None when there is no room.
    ///
    /// When it is [recalled](Users::recalled) it lets go of what it holds, such as keys, and ends. After
    /// [`ENDS_WITHIN`](oxiflipper_usb::ENDS_WITHIN), or without a cable, it is dropped wherever it is. When a cable goes in
    /// again it starts anew.
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'static Arena) -> Option<Placed<'s>>;
}

/// The same for who does not ask where the memory and the code come from. The code of one that [`at_cable`](super::at_cable)
/// has comes from the card each time, and of any other it is in the flash. What can be several things says with `As` which.
#[allow(dead_code, reason = "as above")]
pub trait Acts<As = ()> {
    async fn act(&self, stage: Stage<'_>);
}

impl<R: Acts> Role for R {
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        Placed::new(arena, || self.act(stage))
    }
}

/// The command line, for a role that has it on the first of two ports.
#[allow(dead_code, reason = "as above")]
pub trait CommandLine {
    /// Goes on for as long as a program has the port open, and may be dropped wherever it is.
    async fn session(&self, port: &mut Serial<'_>, guest: &Guest<'_>);
}

/// How long after there was no memory for a role to look again. Nobody says when some is free.
pub const TRIES_AGAIN: Duration = Duration::from_secs(1);

/// The usual role is there whenever nobody claimed the cable for another one.
#[embassy_executor::task(name = "cable", embassy_executor = oxiflipper_firmware_lasting)]
pub async fn run(users: &'static Users, wires: &'static Cable, arena: &'static Arena, usual: &'static dyn Role) {
    // For good. The clocks go on only while a role is there, so this turn does not hold them.
    let wires = wires.take_asleep().await;
    loop {
        // Before it asks, so that what was wanted only meanwhile takes no memory.
        Timer::at(wires.free_at()).await;
        let part = users.next().await;
        let role = part.role.unwrap_or(usual);
        let mut playing = role.play(Stage { wires: &wires, users }, arena);
        users.has_room(playing.is_some());
        let Some(role) = &mut playing else {
            select(Timer::after(TRIES_AGAIN), users.recalled()).await;
            continue;
        };
        // Whether it is recalled comes first, so that a role without a cable does nothing any more.
        match select(users.recalled(), &mut *role).await {
            Either::First(()) if users.look().plug.is_some() => _ = select(role, Timer::after(ENDS_WITHIN)).await,
            Either::First(()) => {}
            Either::Second(()) => {
                drop(playing);
                part.is_over();
            }
        }
    }
}
