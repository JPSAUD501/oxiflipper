// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "look"))]

pub use oxiflipper_area_look::Look;
use oxiflipper_area_look::{self as look, Bench, Tools};
use oxiflipper_ports::{Backlight, Files};
use oxiflipper_theme::Fitting;
use oxiflipper_ui::Ending;

use crate::{Job, ended};

pub struct LookPorts<'p> {
    pub files: Files<'p>,
    pub backlight: &'p dyn Backlight,
    /// Its files are of a desk that the owner of the theme does not use, because a work waits for that one.
    pub fitting: &'p Fitting,
}

pub(crate) async fn work(job: &mut Job<'_, Look>) -> Ending {
    let LookPorts { files, backlight, fitting } = &mut job.ports;
    // It keeps names out of the tables of this part, so it may not be there for longer than the part.
    let mut bench = Bench::new();
    let tools = Tools { files, bench: &mut bench, backlight: *backlight, fitting };
    let done = job.stop.race(|| look::work(job.work, job.permit, tools, &job.tell)).await;
    done.map_or(Ending::Stopped, ended)
}
