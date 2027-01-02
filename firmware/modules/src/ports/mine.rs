// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "mine"))]

use core::pin::pin;

use oxiflipper_app::Outbox;
pub use oxiflipper_area_home::Mine;
use oxiflipper_area_home::mine::{self, Found};
use oxiflipper_ports::{
    Files,
    mods::{Mods, Shelf},
};
use oxiflipper_ui::Ending;

use crate::{Job, ended};

pub struct MinePorts<'p> {
    pub files: Files<'p>,
    pub shelf: &'p dyn Shelf,
    /// Whether this device has the screen of a place.
    pub has: &'p dyn Fn(&str) -> bool,
}

/// The rows that a page has room for, how many there are, and what the mods among them say of themselves.
const AT_ONCE: usize = 8;

pub(crate) async fn work(job: Job<'_, Mine>) -> Ending {
    let MinePorts { mut files, shelf, has } = job.ports;
    let mut mods = Mods::new(shelf);
    let outbox = Outbox::<Found, AT_ONCE>::new();
    let mut put = |found| outbox.put(found);
    let work = pin!(mine::run_rows(&mut files, &mut mods, job.work, has, &mut put));
    job.stop.race(|| outbox.empty_into(&job.tell, work)).await.map_or(Ending::Stopped, ended)
}

/// What is told once, such as the first start.
pub(crate) async fn work_once(job: Job<'_, Mine>) -> Ending {
    let mut files = job.ports.files;
    let outbox = Outbox::<Found, AT_ONCE>::new();
    let mut put = |found| outbox.put(found);
    let work = pin!(mine::run_once(&mut files, job.work, &mut put));
    job.stop.race(|| outbox.empty_into(&job.tell, work)).await.map_or(Ending::Stopped, ended)
}
