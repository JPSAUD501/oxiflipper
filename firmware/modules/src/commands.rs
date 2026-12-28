// SPDX-License-Identifier: GPL-3.0-only

//! The commands of the cable that are on the card: each family is a part of its own, with its words and its job. The
//! firmware has their names and their help, and `oxiflipper_operations` has what the two sides say to each other.

use core::future::Future;

use oxiflipper_operations::{
    BuzzerDrivers, Calls, InfraredDrivers, PinsDrivers, RfidDrivers, serve_buzzer, serve_infrared, serve_pins,
    serve_rfid,
};
use oxiflipper_ui::Ending;

use crate::entry::Head;

/// A family of commands, as the firmware knows it.
pub trait Family {
    const FILE: &'static str;
    /// What its job is done with, all of it behind a `dyn`.
    type Drivers<'d>;
}

/// The code of a family. The list of them writes it.
pub trait Serves: Family + Sized {
    /// It goes on until it is dropped.
    fn serve(visit: Visit<'_, Self>) -> impl Future<Output = Ending>;
}

/// The time that commands are there, for one line of the person or only to read it.
pub struct Visit<'v, F: Family> {
    pub calls: &'v Calls,
    /// None as long as nothing may begin.
    pub drivers: Option<F::Drivers<'v>>,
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
    Infrared, "infrared-commands.mod", for<'d> InfraredDrivers<'d>, serve_infrared;
    Rfid, "rfid-commands.mod", for<'d> RfidDrivers<'d>, serve_rfid;
    Buzzer, "buzzer-commands.mod", for<'d> BuzzerDrivers<'d>, serve_buzzer;
    Pins, "pins-commands.mod", for<'d> PinsDrivers<'d>, serve_pins;
}
