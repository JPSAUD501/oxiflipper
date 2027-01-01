// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "computer"))]

use core::pin::pin;

use oxiflipper_app::Outbox;
pub use oxiflipper_area_computer::Computer;
use oxiflipper_area_computer::{self as computer, Found, Tools};
use oxiflipper_badusb::Layout;
use oxiflipper_ports::{Card, Clock, Random, computer::Computer as Port};
use oxiflipper_ui::{By, Ending, Told};

use super::pass_on;
use crate::Job;

pub struct ComputerPorts<'p> {
    pub computer: &'p dyn Port,
    pub clock: &'p dyn Clock,
    pub random: &'p dyn Random,
    /// The one that the person chose in the settings.
    pub layout: &'p Layout,
    pub card: &'p dyn Card,
    /// Whose work it is, as its order says.
    pub by: By,
}

/// What it knows of the computer, what it let go of, and how the link is, twice.
const AT_ONCE: usize = 4;

pub(crate) async fn work(job: Job<'_, Computer>) -> Ending {
    let ComputerPorts { computer, clock, random, layout, card, by } = job.ports;
    let tools = Tools { computer, clock, random, layout, card, by, stop: job.stop };
    let outbox = Outbox::<Found, AT_ONCE>::new();
    let tell = |told: Told<Found>| pass_on(told, &outbox, &job.tell);
    outbox.empty_into(&job.tell, pin!(computer::work(job.work, job.permit, tools, &tell))).await
}
