// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "settings"))]

use core::pin::pin;

use oxiflipper_app::Outbox;
pub use oxiflipper_area_settings::Settings;
use oxiflipper_area_settings::{self as settings, Found};
use oxiflipper_ports::{Clock, Files, machine::Machine};
use oxiflipper_ui::Ending;

use super::pass_on;
use crate::Job;

pub struct SettingsPorts<'p> {
    pub files: Files<'p>,
    pub clock: &'p dyn Clock,
    /// It lets go of the card, formats it, and starts again, so it is in the flash.
    pub machine: &'p dyn Machine,
}

/// A page looks at two things at most, and each of them is told as one.
const AT_ONCE: usize = 4;

pub(crate) async fn work(job: &mut Job<'_, Settings>) -> Ending {
    let SettingsPorts { files, clock, machine } = &mut job.ports;
    let outbox = Outbox::<Found, AT_ONCE>::new();
    let mut put = |told| pass_on(told, &outbox, &job.tell);
    let does = settings::run(job.work, job.permit, (*clock, *machine, files), job.stop, &mut put);
    outbox.empty_into(&job.tell, pin!(does)).await
}

/// For the screens that only say what is known.
pub(crate) async fn look(job: &mut Job<'_, Settings>) -> Ending {
    let SettingsPorts { clock, machine, .. } = job.ports;
    let outbox = Outbox::<Found, AT_ONCE>::new();
    let mut put = |told| pass_on(told, &outbox, &job.tell);
    let does = settings::look(job.work, clock, machine, job.stop, &mut put);
    outbox.empty_into(&job.tell, pin!(does)).await
}
