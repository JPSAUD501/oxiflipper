// SPDX-License-Identifier: GPL-3.0-only

//! The parts of the firmware that are on the SD card: which there are, and where each of them and the firmware meet.
//! docs/architecture/modules.md says how an area gets here.

#![no_std]
#![deny(unsafe_code)]

#[macro_use]
mod list;
mod entry;
#[cfg(feature = "code")]
mod panic;

use oxiflipper_area_badusb::{self as badusb, Badusb};
use oxiflipper_area_computer::Computer;
use oxiflipper_area_diagnostics::{Diagnostics, job as diagnostics};
use oxiflipper_area_files::{self as files, Files};
use oxiflipper_area_find::Find;
use oxiflipper_area_ibutton::Ibutton;
use oxiflipper_area_infrared::Infrared;
use oxiflipper_area_login::Login;
use oxiflipper_area_look::{self as look, Look};
use oxiflipper_area_mods::Mods;
use oxiflipper_area_pins::{self as pins, Pins};
use oxiflipper_area_subghz::{self as subghz, Subghz};
use oxiflipper_area_update::{self as update, Update};
use oxiflipper_packages as packages;
use oxiflipper_ports::{Card, Clock, Permit};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::Ending;
use oxiflipper_update::Workspace;

pub use entry::{Begun, Head, Job, Panicked, Part, Works, ended};
pub use list::Listed;

parts! {
    // An area, and what its works are done with. Below it is a line for each of its parts: the number that `Area::code`
    // knows it by, its file, and what does its works. A part whose works are done by whoever has the driver says no more
    // than its file.
    Infrared {
        0, "infrared.mod";
    }
    Subghz, for<'p> subghz::Tools<'p, oxiflipper_ui::Permit> {
        0, "subghz.mod", |job| simple(subghz::work(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
    }
    Ibutton {
        0, "ibutton.mod";
        1, "ibutton-copy.mod";
    }
    Files, for<'p> (&'p dyn Card, &'p dyn Clock, &'p mut Workspace) {
        0, "files.mod", |job| async {
            let (card, clock, space) = job.ports;
            files::Worker { card, clock, stop: job.stop, tell: &job.tell }.run(job.work, job.held, job.permit, space).await
        };
    }
    Badusb, for<'p> badusb::Ports<'p> {
        0, "badusb.mod", |job| simple(badusb::work(job.work, job.permit, job.ports, job.held, job.stop, &mut || (job.later)(), &job.tell));
    }
    Computer {
        0, "computer.mod";
    }
    Login {
        0, "login.mod";
    }
    Pins, for<'p> pins::Parts<'p> {
        0, "pins.mod", |job| simple(pins::perform(job.work, job.ports, job.held, job.permit.map(|permit| permit as &dyn Permit), job.stop, &job.tell));
    }
    Mods {
        0, "mods.mod";
    }
    Find {
        0, "find.mod";
    }
    Look, for<'p> look::Tools<'p, 'p> {
        0, "look.mod", |job| async {
            match job.stop.race(|| look::work(job.work, job.permit, job.ports, &job.tell)).await {
                Ok(done) => ended(done),
                Err(_) => Ending::Stopped,
            }
        };
    }
    Update, for<'p> (packages::Ports<'p>, &'p mut Workspace) {
        0, "update.mod", |job| async {
            let (ports, space) = job.ports;
            let program = job.permit.and_then(|permit| permit.program()).map(|name| name.as_str());
            let asker = packages::Asker { permit: job.permit.map(|permit| permit as &dyn Permit), program };
            update::work(job.work, ports, asker, space, job.stop, &job.tell).await
        };
    }
    Diagnostics, for<'p> diagnostics::Ports<'p> {
        0, "diagnostics.mod", |job| simple(diagnostics::run(job.work, job.later, job.permit, job.ports, job.held, job.stop, &job.tell));
    }
}

/// For a work that only says what went wrong.
async fn simple(work: impl Future<Output = Result<(), ProblemCode>>) -> Ending {
    ended(work.await)
}
