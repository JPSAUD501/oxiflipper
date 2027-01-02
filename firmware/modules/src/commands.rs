// SPDX-License-Identifier: GPL-3.0-only

//! The commands of the cable that are on the card: each family is a part of its own, with its words and its job. The
//! firmware has their names and their help, and `oxiflipper_operations` has what the two sides say to each other.

#![cfg(any(not(feature = "code"), feature = "commands"))]

use core::future::Future;

use oxiflipper_area_nfc::parts::typed;
use oxiflipper_modules::Group;
use oxiflipper_operations::{
    BuzzerDrivers, Calls, ContactsDrivers, InfraredDrivers, NfcDrivers, NfcFileDrivers, PinsDrivers, RfidDrivers,
    SubGhzDrivers, UnpackDrivers, UpdateDrivers, serve_bluetooth, serve_buzzer, serve_contacts, serve_copies,
    serve_infrared, serve_infrared_files, serve_infrared_universal, serve_nfc, serve_nfc_files, serve_nfc_pages,
    serve_pins, serve_rfid, serve_rfid_acts, serve_rfid_raw, serve_rfid_writes, serve_subghz, serve_subghz_chat,
    serve_subghz_files, serve_subghz_keys, serve_subghz_sends, serve_unpacking,
};
use oxiflipper_ui::Ending;

use crate::OwnStack;
#[cfg(feature = "code")]
use crate::entry::Head;
pub use crate::{
    antenna::{Acts, LentAntenna, Talks},
    card_works::{CardJob, file_of},
    key_pins::KeyPins,
    ports::bluetooth::{LentTests, Tests},
};

/// What the parts of a few families are done with. They are as good as one for whoever brings them: only the file is
/// another one.
pub trait Kit: 'static {
    /// No other has it.
    const NUMBER: u8;
    /// All of it behind a `dyn`. Most of them are there without any too, only to read a line.
    type Drivers<'d>;
}

/// One of the files of these parts, of whichever kit.
#[derive(Clone, Copy)]
pub struct File(u8);

impl File {
    /// The name of the [`Group`] that all of them are. No area is called so.
    pub const GROUP: &'static str = "commands";

    pub const fn number(self) -> u8 {
        self.0
    }
}

/// The code of a family. The list of them writes it.
pub trait Serves: 'static {
    const FILE: File;
    type Kit: Kit;
    /// It goes on until it is dropped, unless the kit says more.
    fn serve(visit: Visit<'_, Self::Kit>) -> impl Future<Output = Ending>;
}

/// The time that commands are there, for one line of the person or only to read it.
///
/// It is as [`Job`](crate::entry::Job) in its place.
#[repr(align(8))]
pub struct Visit<'v, K: Kit> {
    pub calls: &'v Calls,
    pub drivers: K::Drivers<'v>,
}

macro_rules! kits {
    ($($(#[$of:meta])* $Kit:ident, for<$d:lifetime> $drivers:ty {
        $($(#[$about:meta])* $name:ident, $file:literal, $serve:expr;)+
    })+) => {
        impl File {
            pub(crate) const LIST: Group = Group { name: Self::GROUP, files: &[$($($file),+),+] };
        }

        /// The kits in the order of their numbers.
        #[allow(clippy::enum_variant_names, reason = "they are the names of the types")]
        enum Kits { $($Kit),+ }

        /// The parts in the order of their files.
        #[allow(clippy::enum_variant_names, reason = "as above")]
        enum Files { $($($name),+),+ }

        $(
        $(#[$of])*
        pub struct $Kit;

        impl Kit for $Kit {
            const NUMBER: u8 = Kits::$Kit as u8;
            type Drivers<$d> = $drivers;
        }

        $(
            $(#[$about])*
            pub struct $name;

            impl Serves for $name {
                const FILE: File = File(Files::$name as u8);
                type Kit = $Kit;

                async fn serve(Visit { calls, drivers }: Visit<'_, $Kit>) -> Ending {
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
        )+
        )+
    };
}

/// A work of the area of NFC, without its screens.
macro_rules! typed {
    ($name:ident) => {
        async |_: &Calls, CardJob { one, ports }: CardJob<'_>| {
            typed::$name(one.work, one.permit, ports, one.held, one.stop, &one.found.tell()).await
        }
    };
}

kits! {
    InfraredKit, for<'d> Option<InfraredDrivers<'d>> {
        Infrared, "infrared-commands.mod", serve_infrared;
        InfraredUniversal, "infrared-universal-commands.mod", serve_infrared_universal;
        InfraredFiles, "infrared-files-commands.mod", serve_infrared_files;
    }
    RfidKit, for<'d> Option<RfidDrivers<'d>> {
        Rfid, "rfid-commands.mod", serve_rfid;
        RfidWrites, "rfid-write-commands.mod", serve_rfid_writes;
        RfidActs, "rfid-act-commands.mod", serve_rfid_acts;
        RfidRaw, "rfid-raw-commands.mod", serve_rfid_raw;
    }
    IbuttonKit, for<'d> Option<ContactsDrivers<'d, &'d mut (dyn KeyPins + 'd)>> {
        Ibutton, "ibutton-commands.mod", serve_contacts;
    }
    SubghzKit, for<'d> Option<SubGhzDrivers<'d>> {
        Subghz, "subghz-commands.mod", serve_subghz;
        SubghzSends, "subghz-send-commands.mod", serve_subghz_sends;
        SubghzFiles, "subghz-file-commands.mod", serve_subghz_files;
        SubghzChat, "subghz-chat-commands.mod", serve_subghz_chat;
        SubghzKeys, "subghz-key-commands.mod", serve_subghz_keys;
    }
    NfcKit, for<'d> Option<NfcDrivers<'d, LentAntenna<'d>>> {
        Nfc, "nfc-commands.mod", serve_nfc;
        NfcPages, "nfc-pages-commands.mod", serve_nfc_pages;
    }
    /// Its command leaves when a part below has to do something, and comes again after that.
    NfcFilesKit, for<'d> NfcFileDrivers<'d> {
        NfcFiles, "nfc-file-commands.mod", async |calls: &Calls, drivers: NfcFileDrivers<'_>| {
            serve_nfc_files(calls, drivers).await;
            Ending::Done
        };
    }
    /// These have no line. Each does what the command before left on its [`CardDesk`](oxiflipper_operations::CardDesk).
    CardWorksKit, for<'d> CardJob<'d> {
        CardScans, "nfc-scan-work.mod", typed!(scans);
        ScansBlocks, "nfc-scan-blocks-work.mod", typed!(scans_blocks);
        ReadsTags, "nfc-read-tag-work.mod", typed!(reads_tags);
        ReadsBlocks, "nfc-read-blocks-work.mod", typed!(reads_blocks);
        ReadsOthers, "nfc-read-other-work.mod", typed!(reads_others);
        UnlocksTags, "nfc-unlock-tag-work.mod", typed!(unlocks_tags);
        UnlocksSlix, "nfc-unlock-slix-work.mod", typed!(unlocks_slix);
        UnlocksFelica, "nfc-unlock-felica-work.mod", typed!(unlocks_felica);
        SavesTags, "nfc-save-tag-work.mod", typed!(saves_tags);
        SavesOthers, "nfc-save-other-work.mod", typed!(saves_others);
        OpensCards, "nfc-open-work.mod", typed!(opens);
        ActsAsTag, "nfc-act-tag-work.mod", typed!(acts_as_tag);
        ActsAsType4, "nfc-act-type4-work.mod", typed!(acts_as_type_4);
        ActsAsV, "nfc-act-v-work.mod", typed!(acts_as_v);
        ActsAsFelica, "nfc-act-felica-work.mod", typed!(acts_as_felica);
        ActsAsNumber, "nfc-act-number-work.mod", typed!(acts_as_number);
    }
    BluetoothKit, for<'d> LentTests<'d> {
        Bluetooth, "bluetooth-commands.mod", serve_bluetooth;
    }
    BuzzerKit, for<'d> Option<BuzzerDrivers<'d>> {
        Buzzer, "buzzer-commands.mod", serve_buzzer;
    }
    PinsKit, for<'d> Option<PinsDrivers<'d>> {
        Pins, "pins-commands.mod", serve_pins;
    }
    CopiesKit, for<'d> Option<UpdateDrivers<'d>> {
        Copies, "update-copy-commands.mod", |calls, drivers| serve_copies(calls, drivers, &OwnStack::<{ 6144 / 4 }>);
    }
    UnpackingKit, for<'d> UnpackDrivers<'d> {
        /// It does what is asked of [`Unpacking`](oxiflipper_operations::Unpacking), by programs too, and has no line.
        Unpacking, "unpacking-commands.mod", |_, drivers| serve_unpacking(drivers, &OwnStack::<{ 4096 / 4 }>);
    }
}
