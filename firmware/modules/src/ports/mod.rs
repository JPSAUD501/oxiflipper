// SPDX-License-Identifier: GPL-3.0-only

//! What the works of an area are done with, one file for each area. Whoever has the drivers gives all of it, whichever part
//! it is.

mod badusb;
mod bluetooth;
pub mod computer;
mod diagnostics;
pub mod files;
pub mod find;
pub mod ibutton;
pub mod login;
pub mod look;
pub mod mods;
mod nfc;
mod pins;
mod rfid;
mod subghz;
pub mod update;

use oxiflipper_app::{Outbox, Tell};
use oxiflipper_ui::Told;

pub use badusb::BadusbPorts;
pub use bluetooth::{LentTests, Tests};
pub use computer::ComputerPorts;
pub use diagnostics::DiagnosticsPorts;
pub use files::FilesPorts;
pub use find::{FindPorts, Keeps};
pub use ibutton::IbuttonPorts;
pub use login::LoginPorts;
pub use look::LookPorts;
pub use mods::ModsPorts;
pub use nfc::{Antenna, Lent, NfcPorts};
pub use pins::PinsPorts;
pub use rfid::RfidPorts;
pub use subghz::SubghzPorts;
pub use update::UpdatePorts;

/// Passes on what a work says that cannot wait while it does.
fn pass_on<F, const FACTS: usize>(told: Told<F>, outbox: &Outbox<F, FACTS>, tell: &Tell<'_, F>) {
    match told {
        Told::Found(found) => outbox.put(found),
        Told::Progress { done, total } => tell.progress(done, total),
        // The work gives its end to whoever waits for it.
        Told::Over(_) => {}
    }
}
