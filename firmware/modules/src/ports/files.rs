// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "files"))]

use oxiflipper_app::Tell;
use oxiflipper_archive::WINDOW;
pub use oxiflipper_area_files::Files;
use oxiflipper_area_files::{Found, Worker};
use oxiflipper_ports::{Card, Clock, Images, Stop, apart};
use oxiflipper_ui::Ending;

use crate::Job;

pub struct FilesPorts<'p> {
    pub card: &'p dyn Card,
    /// None for a work that opens no disk image, as `Work::may_open_image` says.
    pub images: Option<&'p dyn Images>,
    pub clock: &'p dyn Clock,
    /// Only for a work that [needs it](oxiflipper_area_files::Work::needs_window). It is as large as half of a part.
    pub window: Option<&'p mut [u8; WINDOW]>,
}

impl<'p> FilesPorts<'p> {
    pub(crate) fn worker(&self, stop: &'p Stop, tell: &'p Tell<'p, Found>) -> Worker<'p> {
        Worker { card: self.card, images: self.images, clock: self.clock, stop, tell }
    }
}

pub(crate) async fn unpack(job: &mut Job<'_, Files>) -> Ending {
    let worker = job.ports.worker(job.stop, &job.tell);
    let window = job.ports.window.as_deref_mut();
    apart(|| worker.run_unpacking(job.work, job.permit, window)).await
}
