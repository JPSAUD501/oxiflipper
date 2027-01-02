// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "scripts"))]

pub use oxiflipper_area_scripts::Scripts;
use oxiflipper_area_scripts::{LooksPorts, engine::Standing, look};
use oxiflipper_ports::{Files, Stand};
use oxiflipper_ui::Ending;

use crate::Job;

pub struct ScriptsPorts<'p> {
    pub files: Files<'p>,
    /// What the engine, which is in the flash, says of the scripts that it has.
    pub standing: &'p mut Standing,
    /// The work is plain code, and whoever waits for it does so on this stack.
    pub here: Stand<'p>,
}

pub(crate) async fn work(job: Job<'_, Scripts>) -> Ending {
    let ScriptsPorts { files, standing, here } = job.ports;
    look(job.work, LooksPorts { files, here, standing }, &job.tell)
}
