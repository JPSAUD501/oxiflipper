// SPDX-License-Identifier: GPL-3.0-only

//! More pieces beside the theme: the commands of the command line that are in no part, and what is there for as long as an
//! app is. `src/start.rs` starts none of them yet, so they are only linked.

use core::pin::pin;

#[cfg(feature = "apps")]
use oxiflipper_modules::Refusal;
use oxiflipper_operations::{Absent, Calls, Family, UpdateDrivers, serve_device, serve_files, serve_updates};
#[cfg(feature = "apps")]
use oxiflipper_storage::Error;

use crate::{
    arena::Arena,
    card::Keeper,
    kept::Kept,
    piece::{Piece, load, piece},
    platform::commands::{self, Asked, Code, Drivers, Served, in_parts},
    ports::device::{self, Files, Own},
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

/// `storage`.
struct StorageCommand;
piece!(StorageCommand, "storage-command.piece", owns "crates/device/src/files.rs");

// SAFETY: what stays is the answer as bytes, what the line wants, as numbers and words that are copied, and wakers, which are
// of the executor.
unsafe impl Piece for StorageCommand {
    type Job<'j> = (&'j Calls, &'static Files);
    type Done = ();

    async fn perform((calls, files): Self::Job<'_>) {
        serve_files(calls, files).await
    }
}

/// The commands about the device that nobody needs when it has no card.
struct DeviceCommand;
piece!(DeviceCommand, "device-commands.piece", owns "crates/device/src/about.rs" "crates/device/src/commands.rs");

// SAFETY: as for `storage`. What they set of the device are numbers.
unsafe impl Piece for DeviceCommand {
    type Job<'j> = (&'j Calls, &'static Own, &'static Files);
    type Done = ();

    async fn perform((calls, own, files): Self::Job<'_>) {
        serve_device(calls, device::Asked(own), files).await
    }
}

/// The drivers for the commands that are parts, with what brings those, in a piece for each radio.
macro_rules! of_radios {
    ($($Commands:ident, $name:literal, $radio:ident, $file:literal;)+) => {$(
        struct $Commands;
        piece!($Commands, $name, owns $file);

        // SAFETY: what goes out is why there is no command, as a number. All that it takes of the bench goes back when it
        // ends, what its interrupts call is in the firmware, and what a part has of its drivers ends before they do.
        unsafe impl Piece for $Commands {
            type Job<'j> = Asked<'j>;
            type Done = Absent;

            async fn perform(asked: Self::Job<'_>) -> Absent {
                in_parts::$radio::bring(asked).await
            }
        }
    )+};
}
of_radios! {
    Infrared, "infrared-commands.piece", infrared, "firmware/src/platform/commands/in_parts/infrared.rs";
    Rfid, "rfid-commands.piece", rfid, "firmware/src/platform/commands/in_parts/rfid.rs";
    Ibutton, "ibutton-commands.piece", ibutton, "firmware/src/platform/commands/in_parts/ibutton.rs";
    Nfc, "nfc-commands.piece", nfc, "firmware/src/platform/commands/in_parts/nfc.rs";
    Subghz, "subghz-commands.piece", subghz, "firmware/src/platform/commands/in_parts/subghz.rs";
    Others, "other-commands.piece", others, "firmware/src/platform/commands/in_parts/others.rs";
}

async fn bring(asked: Asked<'_>) -> Absent {
    let (Code { calls, arena, keeper, .. }, &mut Drivers { own, files, .. }, wanted) = asked;
    match wanted.family {
        Family::Files => commands::beside(pin!(until_taken(arena, keeper, StorageCommand, (calls, files)))).await,
        Family::Device => commands::beside(pin!(until_taken(arena, keeper, DeviceCommand, (calls, own, files)))).await,
        Family::Updates => {
            commands::updates(asked, async |drivers| until_taken(arena, keeper, Update, (calls, drivers)).await).await
        }
        Family::Infrared | Family::InfraredUniversal | Family::InfraredFiles => of_radio::<Infrared>(asked).await,
        Family::Rfid | Family::RfidWrites | Family::RfidActs | Family::RfidRaw => of_radio::<Rfid>(asked).await,
        Family::Ibutton => of_radio::<Ibutton>(asked).await,
        Family::Nfc | Family::NfcPages | Family::NfcFiles => of_radio::<Nfc>(asked).await,
        Family::Subghz | Family::SubghzSends | Family::SubghzFiles | Family::SubghzChat | Family::SubghzKeys => {
            of_radio::<Subghz>(asked).await
        }
        Family::Bluetooth | Family::Buzzer | Family::Pins | Family::Copies => of_radio::<Others>(asked).await,
    }
}

async fn of_radio<P: for<'j> Piece<Job<'j> = Asked<'j>, Done = Absent>>(asked: Asked<'_>) -> Absent {
    match load::<P>(asked.0.arena, asked.0.keeper).await {
        Ok(code) => code.perform(asked).await,
        Err(refusal) => commands::why(refusal),
    }
}

/// Commands never leave by themselves.
async fn until_taken<P: Piece>(arena: &'static Arena, keeper: &'static Keeper, _: P, job: P::Job<'_>) -> Served {
    load::<P>(arena, keeper).await.map_err(commands::why)?.perform(job).await;
    Err(Absent::Unread)
}

#[embassy_executor::task]
pub async fn commands(code: Code, drivers: Drivers) {
    let brings = async |asked: Asked<'_>| match Kept::new(code.arena, || bring(asked)) {
        Some(mut brings) => brings.pinned().await,
        None => Absent::NoRoom,
    };
    commands::keep(code, drivers, brings).await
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
