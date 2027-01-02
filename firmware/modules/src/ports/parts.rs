// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "parts"))]

pub use oxiflipper_area_parts::Parts;
use oxiflipper_packages as packages;
use oxiflipper_ports::{Errands as _, parts};
use oxiflipper_ui::Ending;

use crate::{Job, OwnStack};

#[derive(Clone, Copy)]
pub struct PartsPorts<'p> {
    pub device: packages::Ports<'p>,
    pub parts: &'p dyn parts::Parts,
}

/// In words. `cargo budget --stack` says what it needs.
const STACK: usize = 4096 / 4;

pub(crate) async fn work(job: &mut Job<'_, Parts>) -> Ending {
    let PartsPorts { device, parts } = job.ports;
    OwnStack::<STACK>.run(job.stop, |here| oxiflipper_area_parts::work(job.work, device, parts, here, &job.tell)).await
}
