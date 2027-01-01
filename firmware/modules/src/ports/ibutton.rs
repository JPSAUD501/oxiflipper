// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "ibutton"))]

pub use oxiflipper_area_ibutton::Ibutton;
use oxiflipper_area_ibutton::{Bench, Shelf};
use oxiflipper_ports::{Clock, Files};
use oxiflipper_ui::Ending;

use crate::Job;
pub use crate::key_pins::KeyPins;

pub struct IbuttonPorts<'p> {
    pub pins: &'p mut dyn KeyPins,
    pub files: Files<'p>,
    pub clock: &'p dyn Clock,
    pub shelf: &'p mut Shelf,
    /// Which time that an area opened the work is for, as its order says.
    pub opening: u32,
}

pub(crate) async fn work(job: Job<'_, Ibutton>) -> Ending {
    let IbuttonPorts { mut pins, files, clock, shelf, opening } = job.ports;
    let mut bench = Bench { contact: &mut pins, files, clock, shelf };
    bench.run(job.work, opening, job.permit, job.stop, &job.tell).await
}

pub(crate) async fn copy(job: Job<'_, Ibutton>) -> Ending {
    let IbuttonPorts { mut pins, files, clock, shelf, opening } = job.ports;
    let mut bench = Bench { contact: &mut pins, files, clock, shelf };
    bench.run_copying(job.work, opening, job.permit, job.stop, &job.tell).await
}
