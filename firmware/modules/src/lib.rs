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
mod ports;

use oxiflipper_area_badusb::{self as badusb, Badusb};
use oxiflipper_area_pins::{self as pins, Pins};
use oxiflipper_ports::Permit;

pub use entry::{Begun, Head, Job, Panicked, Part, Works, ended};
pub use list::Listed;
pub use ports::{BadusbPorts, PinsPorts};

parts! {
    // An area, and what its works are done with. Below it is a line for each of its parts: the number that `Area::code`
    // knows it by, its file, and what does its works.
    Badusb, for<'p> BadusbPorts<'p> {
        0, "badusb.mod", |job| badusb::work(job.work, job.ports.files, job.ports.random, job.stop, &job.tell);
        1, "badusb-script.mod", |job| badusb::work_script(job.work, job.permit, job.ports.script(), job.held, job.stop, &mut || (job.change)(), &job.tell);
    }
    Pins, for<'p> PinsPorts<'p> {
        0, "pins.mod", |job| pins::perform(job.work, job.ports.plain(), job.permit.map(|permit| permit as &dyn Permit), job.stop, &job.tell);
        1, "pins-wired.mod", |job| pins::perform_wired(job.work, job.ports.wired(job.change), job.held, job.permit.map(|permit| permit as &dyn Permit), job.stop, &job.tell);
    }
}
