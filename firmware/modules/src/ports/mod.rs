// SPDX-License-Identifier: GPL-3.0-only

//! What the works of an area are done with, one file for each area. Whoever has the drivers gives all of it, whichever part
//! it is.

pub mod badusb;
pub mod bluetooth;
pub mod computer;
pub mod connection;
pub mod diagnostics;
pub mod files;
pub mod find;
pub mod ibutton;
pub mod infrared;
pub mod login;
pub mod look;
pub mod mine;
pub mod mods;
pub mod nfc;
pub mod parts;
pub mod pins;
pub mod rfid;
pub mod scripts;
pub mod settings;
pub mod subghz;
pub mod update;

use oxiflipper_app::{Outbox, Tell};
use oxiflipper_ui::Told;

/// Passes on what a work says that cannot wait while it does.
#[cfg_attr(feature = "code", allow(dead_code, reason = "not every area has a use for it"))]
fn pass_on<F, const FACTS: usize>(told: Told<F>, outbox: &Outbox<F, FACTS>, tell: &Tell<'_, F>) {
    match told {
        Told::Found(found) => outbox.put(found),
        Told::Progress { done, total } => tell.progress(done, total),
        // The work gives its end to whoever waits for it.
        Told::Over(_) => {}
    }
}
