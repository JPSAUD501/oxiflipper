// SPDX-License-Identifier: GPL-3.0-only

//! Three more pieces beside the theme, each of another kind: one that is there for as long as an app is, one that a program
//! on the cable talks to, and one that an update needs. `src/start.rs` starts none of them yet, so they are only linked.

use oxiflipper_device::updates::Work;
use oxiflipper_modules::Refusal;
use oxiflipper_ports::Card;
use oxiflipper_storage::Error;

use crate::{
    arena::Arena,
    card::Keeper,
    piece::{Piece, load, piece},
    platform::console::{Console, Talk},
    ports::{
        files::OwnDesk,
        updating::{End, Updating, Why},
    },
};

/// What `update` asks for.
struct Update;
piece!(Update, "updating.piece", owns "crates/packages/src/install.rs");

// SAFETY: what stays is the package that the person is asked about, which has names and numbers of its own, and how it ended,
// which is `Stays`. Each signal keeps a waker, and that is of the executor.
unsafe impl Piece for Update {
    type Job<'j> = (&'j Updating, Work, &'j dyn Card);
    type Done = Option<End>;

    async fn perform((updating, work, card): Self::Job<'_>) -> Option<End> {
        updating.carry_out(work, card).await
    }
}

#[embassy_executor::task]
pub async fn update(updating: &'static Updating, mut desk: OwnDesk, arena: &'static Arena, keeper: &'static Keeper) {
    loop {
        let work = updating.next().await;
        let ended = match load::<Update>(arena, keeper).await {
            Ok(code) => code.perform((updating, work, desk.card())).await,
            Err(Refusal::NoRoom) => Some(Err(Why::NoMemory)),
            Err(_) => Some(Err(Why::Unreadable)),
        };
        updating.ends(ended);
    }
}

/// The command line, from when a program opens the port until it is gone.
struct CommandLine;
piece!(CommandLine, "command-line.piece", owns "crates/console/src/keys.rs" "crates/device/src/bluetooth.rs");

// SAFETY: a shell that is closed keeps the lines that were typed, as bytes. What else it has of before is set anew when it
// opens, and nobody reads it until then.
unsafe impl Piece for CommandLine {
    type Job<'j> = (&'j Console, &'j mut Talk);
    type Done = ();

    async fn perform((console, talk): Self::Job<'_>) {
        console.talk(talk).await;
    }
}

#[embassy_executor::task]
pub async fn command_line(console: &'static Console, arena: &'static Arena, keeper: &'static Keeper) {
    let mut talk = console.begin();
    loop {
        console.opened().await;
        // Nobody tells the program yet that there is none.
        if let Ok(code) = load::<CommandLine>(arena, keeper).await {
            code.perform((console, &mut talk)).await;
        }
    }
}

/// What an app has of the pins and of what is on them.
#[cfg(feature = "apps")]
struct AppPins;
#[cfg(feature = "apps")]
piece!(AppPins, "app-pins.piece", owns "firmware/src/ports/app_wires.rs");

// SAFETY: all that it takes goes back when it ends, and with it the name that the header has of whoever has the pins.
#[cfg(feature = "apps")]
unsafe impl Piece for AppPins {
    type Job<'j> = &'static crate::people::World;
    type Done = ();

    async fn perform(world: Self::Job<'_>) {
        crate::apps::wires(world).await;
    }
}

#[cfg(feature = "apps")]
pub async fn app_pins(world: &'static crate::people::World) -> Result<(), Refusal<Error>> {
    load::<AppPins>(world.arena, world.keeper).await?.perform(world).await;
    Ok(())
}
