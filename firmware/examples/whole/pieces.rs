// SPDX-License-Identifier: GPL-3.0-only

//! Three more pieces beside the theme, each of another kind: one that is there for as long as an app is, one that a program
//! on the cable talks to, and one that an update needs. `src/start.rs` starts none of them yet, so they are only linked.

#[cfg(feature = "apps")]
use oxiflipper_modules::Refusal;
use oxiflipper_operations::{Absent, Calls, UpdateDrivers, serve_updates};
#[cfg(feature = "apps")]
use oxiflipper_storage::Error;

use crate::{
    arena::Arena,
    card::Keeper,
    kept::Kept,
    piece::{Piece, load, piece},
    platform::{
        commands::{self, Asked, Code, Drivers},
        console::{Console, Talk},
    },
};

/// The command that installs a package.
struct Update;
piece!(Update, "updating.piece", owns "crates/update/src/check.rs");

// SAFETY: what stays is the package that the person is asked about, which has names and numbers of its own, and the lines that
// the command answered, as bytes. Each signal keeps a waker, and that is of the executor.
unsafe impl Piece for Update {
    type Job<'j> = (&'j Calls, Option<UpdateDrivers<'j>>);
    type Done = ();

    async fn perform((calls, drivers): Self::Job<'_>) {
        serve_updates(calls, drivers).await
    }
}

async fn install(asked: Asked<'_>) -> Absent {
    let Code { calls, arena, keeper, .. } = asked.0;
    let brings = async |drivers: Option<UpdateDrivers<'_>>| match load::<Update>(arena, keeper).await {
        Ok(code) => {
            code.perform((calls, drivers)).await;
            Absent::Unread
        }
        Err(refusal) => commands::why(refusal),
    };
    commands::updates(asked, brings).await
}

#[embassy_executor::task]
pub async fn commands(code: Code, drivers: Drivers) {
    let installs = async |asked: Asked<'_>| match Kept::new(code.arena, || install(asked)) {
        Some(mut installs) => installs.pinned().await,
        None => Absent::NoRoom,
    };
    commands::keep(code, drivers, installs).await
}

/// The command line, from when a program opens the port until it is gone.
struct CommandLine;
piece!(CommandLine, "command-line.piece", owns "crates/device/src/about.rs" "crates/device/src/commands.rs");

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
        match load::<CommandLine>(arena, keeper).await {
            Ok(code) => code.perform((console, &mut talk)).await,
            Err(refusal) => console.says_only(no_command_line(commands::why(refusal))).await,
        }
    }
}

const fn no_command_line(why: Absent) -> &'static str {
    match why {
        Absent::NoCard => "The command line is on the SD card, and there is none in the Flipper",
        Absent::NoRoom => "There is no memory for the command line now. Close what is open on the Flipper first",
        Absent::Busy => "Something else has the SD card, and the command line is on it. Open this port again",
        _ => "The command line is not on the SD card. Copy the files of this firmware to it again",
    }
}

/// What an app has of the antenna for NFC.
#[cfg(feature = "apps")]
struct AppNfc;
#[cfg(feature = "apps")]
piece!(AppNfc, "app-nfc.piece", owns "crates/app-nfc/src/worker.rs" "firmware/src/ports/app_nfc.rs");

// SAFETY: all that it takes of the bench goes back when it ends, and what its interrupts call is in the firmware.
#[cfg(feature = "apps")]
unsafe impl Piece for AppNfc {
    type Job<'j> = &'static crate::people::World;
    type Done = ();

    async fn perform(world: Self::Job<'_>) {
        crate::apps::nfc(world, crate::handed()).await;
    }
}

#[cfg(feature = "apps")]
pub async fn app_nfc(world: &'static crate::people::World) -> Result<(), Refusal<Error>> {
    load::<AppNfc>(world.arena, world.keeper).await?.perform(world).await;
    Ok(())
}
