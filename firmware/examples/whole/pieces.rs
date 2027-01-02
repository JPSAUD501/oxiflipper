// SPDX-License-Identifier: GPL-3.0-only

//! More pieces beside the theme: the commands of the command line that are in no part. `src/start.rs` starts none of them
//! yet, so they are only linked.

use core::pin::pin;

use oxiflipper_operations::{Absent, Calls, Family, UpdateDrivers, serve_device, serve_files, serve_updates};

use crate::{
    arena::Arena,
    card::Keeper,
    kept::Kept,
    piece::{Like, Piece, load, piece},
    platform::commands::{self, Asked, Code, Drivers, INSTALLS_ON, Served, in_parts},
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
        serve_updates(calls, drivers, &INSTALLS_ON).await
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

/// The commands of any radio: one job does for all of them.
type OfARadio = Like<Infrared>;

async fn bring(asked: Asked<'_>) -> Absent {
    let (Code { calls, arena, keeper, .. }, &mut Drivers { own, files, .. }, wanted) = asked;
    let radio = match wanted.family {
        Family::Files => {
            return commands::beside(pin!(until_taken(arena, keeper, StorageCommand, (calls, files)))).await;
        }
        Family::Device => {
            return commands::beside(pin!(until_taken(arena, keeper, DeviceCommand, (calls, own, files)))).await;
        }
        Family::Updates => {
            return commands::updates(asked, async |drivers| {
                until_taken(arena, keeper, Update, (calls, drivers)).await
            })
            .await;
        }
        Family::Infrared | Family::InfraredUniversal | Family::InfraredFiles => OfARadio::of::<Infrared>(),
        Family::Rfid | Family::RfidWrites | Family::RfidActs | Family::RfidRaw => OfARadio::of::<Rfid>(),
        Family::Ibutton => OfARadio::of::<Ibutton>(),
        Family::Nfc | Family::NfcPages | Family::NfcFiles => OfARadio::of::<Nfc>(),
        Family::Subghz | Family::SubghzSends | Family::SubghzFiles | Family::SubghzChat | Family::SubghzKeys => {
            OfARadio::of::<Subghz>()
        }
        Family::Bluetooth | Family::Buzzer | Family::Pins | Family::Copies => OfARadio::of::<Others>(),
    };
    match radio.load(arena, keeper).await {
        Ok(code) => code.perform(asked).await,
        Err(refusal) => commands::why(refusal),
    }
}

/// Commands never leave by themselves.
async fn until_taken<P: Piece>(arena: &'static Arena, keeper: &'static Keeper, _: P, job: P::Job<'_>) -> Served {
    load::<P>(arena, keeper).await.map_err(commands::why)?.perform(job).await;
    Err(Absent::Unread)
}

#[embassy_executor::task(embassy_executor = oxiflipper_firmware_lasting)]
pub async fn commands(code: Code, drivers: Drivers) {
    let brings = async |asked: Asked<'_>| match Kept::new(code.arena, || bring(asked)) {
        Some(mut brings) => brings.pinned().await,
        None => Absent::NoRoom,
    };
    commands::keep(code, drivers, brings).await
}
