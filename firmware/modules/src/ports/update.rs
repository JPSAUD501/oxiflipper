// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_area_update::{self as area, Update, Work};
use oxiflipper_packages::{self as packages, Asker};
use oxiflipper_ports::Permit;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Ending, Permit as Allowed};
use oxiflipper_update::Workspace;

use crate::Job;

pub struct UpdatePorts<'p> {
    pub device: packages::Ports<'p>,
    /// For the works that read a whole package or put something back. It takes as much memory as half of a part.
    pub space: Option<&'p mut Workspace>,
    /// The name of the program that asked. There is none when the person did it.
    pub program: Option<&'p str>,
}

const NO_SPACE: Ending = Ending::Failed(ProblemCode::Failed);

fn asker<'p>(permit: Option<&'p Allowed>, program: Option<&'p str>) -> Asker<'p> {
    Asker { permit: permit.map(|permit| permit as &dyn Permit), program }
}

pub(crate) async fn look(job: Job<'_, Update>) -> Ending {
    let UpdatePorts { device, program, .. } = job.ports;
    area::look(job.work, device, asker(job.permit, program), job.stop, &job.tell).await
}

pub(crate) async fn install(job: Job<'_, Update>) -> Ending {
    let UpdatePorts { device, space, program } = job.ports;
    let asker = asker(job.permit, program);
    match (job.work, space) {
        (Work::WaitForCable, _) => area::wait_for_cable(device, job.stop).await,
        (Work::Recovery(which), _) => area::recover(*which, device, asker, &job.tell).await,
        (work, Some(space)) => area::install(work, device, asker, space, job.stop, &job.tell).await,
        (_, None) => NO_SPACE,
    }
}

pub(crate) async fn backup(job: Job<'_, Update>) -> Ending {
    let UpdatePorts { device, space, program } = job.ports;
    let asker = asker(job.permit, program);
    match (job.work, space) {
        (work @ Work::Restore { .. }, Some(space)) => {
            area::restore(work, device, asker, space, job.stop, &job.tell).await
        }
        (Work::Restore { .. }, None) => NO_SPACE,
        (work, _) => area::keep(work, device, asker, job.stop, &job.tell).await,
    }
}

pub(crate) async fn repair(job: Job<'_, Update>) -> Ending {
    let UpdatePorts { device, space: Some(space), program } = job.ports else { return NO_SPACE };
    area::repair(job.work, device, asker(job.permit, program), space, job.stop, &job.tell).await
}
