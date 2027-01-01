// SPDX-License-Identifier: GPL-3.0-only

//! The commands of the cable that are on the card: each family is a part of its own, with its words and its job. The
//! firmware has their names and their help, and `oxiflipper_operations` has what the two sides say to each other.

#![cfg(any(not(feature = "code"), feature = "commands"))]

use core::future::Future;

use oxiflipper_operations::{
    BuzzerDrivers, Calls, ContactsDrivers, InfraredDrivers, NfcDrivers, PinsDrivers, RfidDrivers, SubGhzDrivers,
    UnpackDrivers, UpdateDrivers, serve_bluetooth, serve_buzzer, serve_contacts, serve_copies, serve_infrared,
    serve_infrared_files, serve_infrared_universal, serve_nfc, serve_nfc_pages, serve_nfc_scan, serve_pins, serve_rfid,
    serve_rfid_acts, serve_rfid_raw, serve_rfid_writes, serve_subghz, serve_subghz_chat, serve_subghz_files,
    serve_subghz_keys, serve_subghz_sends, serve_unpacking,
};
use oxiflipper_ui::Ending;

#[cfg(feature = "code")]
use crate::entry::Head;
pub use crate::{
    antenna::{Antenna, LentAntenna},
    key_pins::KeyPins,
    ports::bluetooth::{LentTests, Tests},
};

/// A family of commands, as the firmware knows it.
pub trait Family {
    const FILE: &'static str;
    /// What its job is done with, all of it behind a `dyn`. Most of them are there without any too, only to read a line.
    type Drivers<'d>;
}

/// The code of a family. The list of them writes it.
pub trait Serves: Family + Sized {
    /// It goes on until it is dropped.
    fn serve(visit: Visit<'_, Self>) -> impl Future<Output = Ending>;
}

/// The time that commands are there, for one line of the person or only to read it.
///
/// It is as [`Job`](crate::entry::Job) in its place.
#[repr(align(8))]
pub struct Visit<'v, F: Family> {
    pub calls: &'v Calls,
    pub drivers: F::Drivers<'v>,
}

macro_rules! families {
    ($($(#[$about:meta])* $name:ident, $file:literal, for<$d:lifetime> $drivers:ty, $serve:expr;)+) => {$(
        $(#[$about])*
        pub struct $name;

        impl Family for $name {
            const FILE: &'static str = $file;
            type Drivers<$d> = $drivers;
        }

        impl Serves for $name {
            async fn serve(Visit { calls, drivers }: Visit<'_, Self>) -> Ending {
                $serve(calls, drivers).await
            }
        }

        #[cfg(feature = "code")]
        #[allow(unsafe_code, reason = "a name can be there twice, and the linker says so")]
        const _: () = {
            // `cargo modules` finds the parts by these names.
            #[unsafe(export_name = $file)]
            static HEAD: Head = Head::commands::<$name>();
        };
    )+};
}

families! {
    Infrared, "infrared-commands.mod", for<'d> Option<InfraredDrivers<'d>>, serve_infrared;
    InfraredUniversal, "infrared-universal-commands.mod", for<'d> Option<InfraredDrivers<'d>>, serve_infrared_universal;
    InfraredFiles, "infrared-files-commands.mod", for<'d> Option<InfraredDrivers<'d>>, serve_infrared_files;
    Rfid, "rfid-commands.mod", for<'d> Option<RfidDrivers<'d>>, serve_rfid;
    RfidWrites, "rfid-write-commands.mod", for<'d> Option<RfidDrivers<'d>>, serve_rfid_writes;
    RfidActs, "rfid-act-commands.mod", for<'d> Option<RfidDrivers<'d>>, serve_rfid_acts;
    RfidRaw, "rfid-raw-commands.mod", for<'d> Option<RfidDrivers<'d>>, serve_rfid_raw;
    Ibutton, "ibutton-commands.mod", for<'d> Option<ContactsDrivers<'d, &'d mut (dyn KeyPins + 'd)>>, serve_contacts;
    Subghz, "subghz-commands.mod", for<'d> Option<SubGhzDrivers<'d>>, serve_subghz;
    SubghzSends, "subghz-send-commands.mod", for<'d> Option<SubGhzDrivers<'d>>, serve_subghz_sends;
    SubghzFiles, "subghz-file-commands.mod", for<'d> Option<SubGhzDrivers<'d>>, serve_subghz_files;
    SubghzChat, "subghz-chat-commands.mod", for<'d> Option<SubGhzDrivers<'d>>, serve_subghz_chat;
    SubghzKeys, "subghz-key-commands.mod", for<'d> Option<SubGhzDrivers<'d>>, serve_subghz_keys;
    Nfc, "nfc-commands.mod", for<'d> Option<NfcDrivers<'d, LentAntenna<'d>>>, serve_nfc;
    NfcScan, "nfc-scan-commands.mod", for<'d> Option<NfcDrivers<'d, LentAntenna<'d>>>, serve_nfc_scan;
    NfcPages, "nfc-pages-commands.mod", for<'d> Option<NfcDrivers<'d, LentAntenna<'d>>>, serve_nfc_pages;
    Bluetooth, "bluetooth-commands.mod", for<'d> LentTests<'d>, serve_bluetooth;
    Buzzer, "buzzer-commands.mod", for<'d> Option<BuzzerDrivers<'d>>, serve_buzzer;
    Pins, "pins-commands.mod", for<'d> Option<PinsDrivers<'d>>, serve_pins;
    Copies, "update-copy-commands.mod", for<'d> Option<UpdateDrivers<'d>>, serve_copies;
    /// It does what is asked of [`Unpacking`](oxiflipper_operations::Unpacking), by programs too, and has no line.
    Unpacking, "unpacking-commands.mod", for<'d> UnpackDrivers<'d>, |_, drivers| serve_unpacking(drivers);
}
