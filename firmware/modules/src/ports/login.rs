// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "login"))]

pub use oxiflipper_area_login::Login;
use oxiflipper_area_login::{Work, job as login};
use oxiflipper_ports::{Asking, Clock, Files, KeyCable};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_u2f::Hid;
use oxiflipper_ui::Ending;

use crate::Job;
pub use crate::login_chip::{Curve, LoginChip};

pub struct LoginPorts<'p> {
    pub cable: &'p mut dyn KeyCable,
    pub files: Files<'p>,
    pub chip: LoginChip<'p>,
    pub clock: &'p dyn Clock,
    /// It has room for the longest message, which is more than a part could keep to itself.
    pub hid: &'p mut Hid,
    pub asking: &'p Asking,
}

pub(crate) async fn work(job: Job<'_, Login>) -> Ending {
    let LoginPorts { cable, files, mut chip, clock, hid, asking } = job.ports;
    match (job.work, job.permit) {
        (Work::Serve { insists }, _) => {
            let parts = login::Parts { cable, files, chip: &mut chip, clock, hid, asking };
            login::serve(parts, *insists, job.stop, &job.tell).await;
        }
        (Work::Make { instead }, Some(permit)) => {
            login::make(files, &mut chip, clock, hid.room(), *instead, permit, &job.tell).await;
        }
        (Work::Make { .. }, None) => return Ending::Failed(ProblemCode::Refused),
    }
    Ending::Done
}
