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
use oxiflipper_area_pins::{self as pins, Pins};
use oxiflipper_ports::Permit;

pub use entry::{Begun, Head, Job, Panicked, Part, Works, ended};
pub use list::Listed;

parts! {
    // An area, and what its works are done with. Below it is a line for each of its parts: the number that `Area::code`
    // knows it by, its file, and what does its works.
    Badusb, for<'p> badusb::Ports<'p> {
        0, "badusb.mod", |job| badusb::work(job.work, job.permit, job.ports, job.held, job.stop, &job.tell);
    }
    Pins, for<'p> pins::Parts<'p> {
        0, "pins.mod", |job| pins::perform(job.work, job.ports, job.held, job.permit.map(|permit| permit as &dyn Permit), job.stop, &job.tell);
    }
}
