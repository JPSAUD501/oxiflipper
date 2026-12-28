// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_area_look::{self as look, Bench, Look, Tools};
use oxiflipper_ports::{Backlight, Files};
use oxiflipper_ui::Ending;

use crate::{Job, ended};

pub struct LookPorts<'p> {
    pub files: Files<'p>,
    pub backlight: &'p dyn Backlight,
}

pub(crate) async fn work(job: Job<'_, Look>) -> Ending {
    let LookPorts { mut files, backlight } = job.ports;
    // It keeps names out of the tables of this part, so it may not be there for longer than the part.
    let mut bench = Bench::new();
    let tools = Tools { files: &mut files, bench: &mut bench, backlight };
    let done = job.stop.race(|| look::work(job.work, job.permit, tools, &job.tell)).await;
    done.map_or(Ending::Stopped, ended)
}
