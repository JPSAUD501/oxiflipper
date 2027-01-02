// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "update"))]

pub use oxiflipper_area_update::Update;
use oxiflipper_area_update::{self as area, Doing, Work};
use oxiflipper_packages::{self as packages, Asker};
use oxiflipper_ports::{Errands as _, Permit};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::Ending;
use oxiflipper_update::Workspace;

use crate::{Job, OwnStack};

pub struct UpdatePorts<'p> {
    pub device: packages::Ports<'p>,
    /// For the works that read a whole package or put something back. It takes as much memory as half of a part.
    pub space: Option<&'p mut Workspace>,
    /// The name of the program that asked. There is none when the person did it.
    pub program: Option<&'p str>,
}

const NO_SPACE: Ending = Ending::Failed(ProblemCode::Failed);

/// In words, for the works of any part. `cargo budget` says what the deepest of them needs.
const STACK: usize = 9216 / 4;

/// Does a work of this area where it can stand still.
async fn standing(
    job: &mut Job<'_, Update>,
    does: impl FnOnce(&Work, Doing<'_>, Option<&mut Workspace>) -> Ending,
) -> Ending {
    let UpdatePorts { device, space, program } = &mut job.ports;
    let permit = job.permit.map(|permit| permit as &dyn Permit);
    let (ports, asker, tell) = (*device, Asker { permit, program: *program }, &job.tell);
    OwnStack::<STACK>
        .run(job.stop, |here| does(job.work, Doing { ports, asker, here, tell }, space.as_deref_mut()))
        .await
}

pub(crate) async fn look(job: &mut Job<'_, Update>) -> Ending {
    standing(job, |work, doing, _| area::look(work, doing)).await
}

pub(crate) async fn install(job: &mut Job<'_, Update>) -> Ending {
    standing(job, |work, doing, space| match (work, space) {
        (Work::WaitForCable, _) => area::wait_for_cable(doing),
        (work, Some(space)) => area::install(work, doing, space),
        (_, None) => NO_SPACE,
    })
    .await
}

pub(crate) async fn backup(job: &mut Job<'_, Update>) -> Ending {
    standing(job, |work, doing, space| match (work, space) {
        (Work::Restore { .. }, Some(space)) => area::restore(work, doing, space),
        (Work::Restore { .. }, None) => NO_SPACE,
        (work, _) => area::keep(work, doing),
    })
    .await
}

pub(crate) async fn repair(job: &mut Job<'_, Update>) -> Ending {
    standing(job, |work, doing, space| match (work, space) {
        (Work::Recovery(which), _) => area::recover(*which, doing),
        (work, Some(space)) => area::repair(work, doing, space),
        (_, None) => NO_SPACE,
    })
    .await
}
